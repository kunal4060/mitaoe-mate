@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.features.docs

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.toComposeImageBitmap
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.readBytes
import kotlinx.cinterop.useContents
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.jetbrains.skia.Image
import platform.CoreGraphics.CGRectMake
import platform.CoreGraphics.CGSizeMake
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSURL
import platform.UIKit.UIDocumentPickerDelegateProtocol
import platform.UIKit.UIDocumentPickerViewController
import platform.UIKit.UIGraphicsImageRenderer
import platform.UIKit.UIGraphicsImageRendererFormat
import platform.UIKit.UIImage
import platform.UniformTypeIdentifiers.UTTypeImage
import platform.UniformTypeIdentifiers.UTTypePDF
import platform.UniformTypeIdentifiers.UTTypeSpreadsheet
import platform.UniformTypeIdentifiers.UTTypeText
import platform.darwin.NSObject
import mitaoemate.core.Doc
import mitaoemate.data.DocImportTooLargeException
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.Platform
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.topViewController
import mitaoemate.ui.showToast

private const val MAX_IMAGE_SIDE = 4096

/** Pixel ceiling for the UIImage fallback draw, as the avatar decode: a tiny file claiming huge dimensions must not allocate width*height*4. */
private const val MAX_SOURCE_PIXELS = 64_000_000.0

/** iOS has no back button: the selection bar's own button ends a selection. */
@Composable
internal actual fun DocsBackHandler(enabled: Boolean, onBack: () -> Unit) = Unit

@Composable
internal actual fun rememberDocImportPicker(onImported: (Doc) -> Unit): () -> Unit {
    val scope = rememberCoroutineScope()
    val currentOnImported by rememberUpdatedState(onImported)
    return rememberFilePicker { url ->
        scope.launch {
            attempt {
                flow("docs.import") { f ->
                    if (url == null) return@flow Log.info(SRC, "import cancelled", f)
                    val doc = savePicked(url, f)
                    Log.info(SRC, "imported", f, mapOf("kind" to doc.kind.name, "bytes" to "${doc.size}", "count" to "${Docs.docs.size}"))
                    currentOnImported(doc)
                }
            }.onFailure { e ->
                Log.warn(SRC, "import failed: ${e::class.simpleName}")
                if (e is DocImportTooLargeException) {
                    showToast("File too large", "Files up to 50 MB can be added to Docs.")
                } else {
                    showToast("Couldn't add that file", "Please try another file.")
                }
            }
        }
    }
}

/** Copies the picker's file into Docs at once: a shared file may only be readable now. */
private suspend fun savePicked(url: NSURL, flow: String): Doc = withContext(Dispatchers.IO) {
    val path = url.path ?: error("not a file")
    val scoped = url.startAccessingSecurityScopedResource()
    try {
        // Copied on disk under the import cap, never read whole into memory:
        // a large picked PDF used to cost twice its size on the heap (the
        // ByteArray, then the NSData copy on write), and the cap was only
        // checked after that allocation.
        Docs.importFile(path, path.substringAfterLast('/'), flow)
    } finally {
        if (scoped) url.stopAccessingSecurityScopedResource()
        // Only the picker's copy, never another app's file.
        if (path.removePrefix("/private").startsWith(NSTemporaryDirectory().removePrefix("/private"))) deleteFileIfExists(path)
    }
}

/** The kinds of file Docs shows. [onPicked] gets the app's own copy of the file, or null when cancelled. */
@Composable
private fun rememberFilePicker(onPicked: (NSURL?) -> Unit): () -> Unit {
    val current by rememberUpdatedState(onPicked)
    // Remembered, since the picker holds its delegate weakly.
    val delegate = remember { PickerDelegate { current(it) } }
    return remember(delegate) {
        {
            val picker = UIDocumentPickerViewController(forOpeningContentTypes = listOf(UTTypePDF, UTTypeImage, UTTypeText, UTTypeSpreadsheet), asCopy = true)
            picker.delegate = delegate
            // Was a silent no-op when there was no presenter: Import simply did nothing.
            val presenter = topViewController()
            when {
                presenter == null -> showToast("Couldn't open the file picker", "Please try again.")
                // A double tap presented a second picker over the first (UIKit drops it
                // with a warning, and the delegate could fire for a picker never seen).
                presenter.presentedViewController != null -> Unit
                else -> presenter.presentViewController(picker, animated = true, completion = null)
            }
        }
    }
}

private class PickerDelegate(private val onPicked: (NSURL?) -> Unit) : NSObject(), UIDocumentPickerDelegateProtocol {
    override fun documentPicker(controller: UIDocumentPickerViewController, didPickDocumentsAtURLs: List<*>) =
        onPicked(didPickDocumentsAtURLs.firstOrNull() as? NSURL)

    override fun documentPickerWasCancelled(controller: UIDocumentPickerViewController) = onPicked(null)
}

@Composable
internal actual fun rememberDocExternalOpener(): suspend (Doc) -> Boolean = { doc -> openDocExternally(doc) }

@Composable
internal actual fun rememberSingleDocSharer(): suspend (Doc) -> Unit = { doc -> shareDocs(listOf(doc)) }

@Composable
internal actual fun rememberMultiDocSharer(): suspend (List<Doc>) -> Unit = { docs -> shareDocs(docs) }

/** Quick Look, whose share button also reaches the apps that open the file. */
private fun openDocExternally(doc: Doc): Boolean {
    val path = Docs.pathOf(doc)
    if (path == null || !Platform.actions.openFile(path, Docs.mimeOf(doc.file))) {
        showMissing()
        return false
    }
    return true
}

private fun shareDocs(docs: List<Doc>) {
    if (docs.isEmpty()) return
    val paths = docs.mapNotNull(Docs::pathOf)
    val doc = docs.singleOrNull()
    val shared = when {
        paths.size < docs.size -> false
        doc != null -> Platform.actions.shareFile(paths.single(), Docs.mimeOf(doc.file), doc.name)
        else -> Platform.actions.shareFiles(paths, "*/*", "${docs.size} documents")
    }
    if (!shared) showMissing()
}

private fun showMissing() = showToast("File missing", "It's no longer in your download folder.")

internal actual fun canOpenDoc(doc: Doc): Boolean = Docs.exists(doc)

internal actual fun loadDocImage(doc: Doc): ImageBitmap = decodeImage(Docs.readBytes(doc)) { Docs.pathOf(doc) }

/** Skia decodes most pictures; UIImage reads the rest (an iPhone's HEIC photos) and shrinks large ones. */
internal fun decodeImage(bytes: ByteArray, path: () -> String?): ImageBitmap {
    val image = runCatching { Image.makeFromEncoded(bytes) }.getOrNull()?.takeIf { maxOf(it.width, it.height) <= MAX_IMAGE_SIDE }
        ?: Image.makeFromEncoded(shrunkPng(path()?.let(UIImage::imageWithContentsOfFile) ?: error("not an image")))
    return image.toComposeImageBitmap()
}

private fun shrunkPng(image: UIImage): ByteArray {
    val (w, h) = image.size.useContents { width * image.scale to height * image.scale }
    if (!w.isFinite() || !h.isFinite() || w <= 0.0 || h <= 0.0 || w * h > MAX_SOURCE_PIXELS) error("not an image")
    val shrink = minOf(1.0, MAX_IMAGE_SIDE / maxOf(w, h))
    // At least 1px a side: a very wide, short image shrank its height under 1 and the
    // renderer produced no PNG (bytes!! then crashed instead of failing the preview).
    val outW = maxOf(1.0, w * shrink)
    val outH = maxOf(1.0, h * shrink)
    val format = UIGraphicsImageRendererFormat().apply { scale = 1.0 }
    val png = UIGraphicsImageRenderer(CGSizeMake(outW, outH), format).PNGDataWithActions {
        image.drawInRect(CGRectMake(0.0, 0.0, outW, outH))
    }
    val bytes = png.bytes ?: error("not an image")
    return bytes.readBytes(png.length.toInt())
}

internal actual fun loadDocText(doc: Doc): String = decodeDocText(Docs.readBytes(doc))

internal actual fun loadDocSpreadsheet(doc: Doc): Map<String, List<List<String>>> =
    throw UnsupportedOperationException("spreadsheets can't be read on iOS yet")
