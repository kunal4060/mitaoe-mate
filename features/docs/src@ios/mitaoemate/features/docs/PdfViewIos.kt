@file:OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)

package mitaoemate.features.docs

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.toComposeImageBitmap
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.autoreleasepool
import kotlinx.cinterop.useContents
import kotlinx.cinterop.usePinned
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import org.jetbrains.skia.ColorAlphaType
import org.jetbrains.skia.ColorType
import org.jetbrains.skia.Image
import org.jetbrains.skia.ImageInfo
import platform.CoreGraphics.CGBitmapContextCreate
import platform.CoreGraphics.CGColorSpaceCreateDeviceRGB
import platform.CoreGraphics.CGColorSpaceRelease
import platform.CoreGraphics.CGContextRelease
import platform.CoreGraphics.CGContextScaleCTM
import platform.CoreGraphics.CGImageAlphaInfo
import platform.Foundation.NSURL
import platform.PDFKit.PDFDocument
import platform.PDFKit.PDFPage
import platform.PDFKit.kPDFDisplayBoxCropBox
import mitaoemate.core.Doc
import mitaoemate.data.Docs

internal actual fun openPdfDocument(doc: Doc): PdfDocument = IosPdfDocument(Docs.pathOf(doc) ?: error("can't open the file"))

/** An open PDF: page sizes up front, pages drawn one at a time (PDFKit isn't thread-safe) each time they scroll in. */
internal class IosPdfDocument(path: String) : PdfDocument {
    private val one = Dispatchers.IO.limitedParallelism(1)
    // Retained for this object's life, not just while the pages are listed:
    // a PDFPage's document reference is weak, so a document only held by a
    // local in the autoreleasepool could be freed once the Kotlin wrapper
    // was collected, leaving later page renders drawing from a dead
    // document (blank/crash) in a long-lived viewer.
    private val document = PDFDocument(uRL = NSURL.fileURLWithPath(path))
    private val pages: List<PDFPage> = autoreleasepool {
        check(!document.isLocked()) { "the PDF needs a password" }
        // PDFDocument init returns nil for a missing/corrupt file instead of
        // throwing (as Android's PdfRenderer does): messaging nil reads as
        // unlocked with zero pages, so a broken file masqueraded as a PDF
        // with no pages instead of failing to open.
        check(document.pageCount > 0uL) { "unreadable PDF" }
        // Not mapNotNull: dropping a page PDFKit won't hand back shifted every
        // later page's index, so page numbers (and the saved page) pointed at
        // the wrong page instead of the file failing as unreadable, as Android.
        (0uL until document.pageCount).map { document.pageAtIndex(it) ?: error("unreadable page") }
    }
    private val sizes = pages.map { it.shownSize() }

    override val ratios: List<Float> = sizes.map { (w, h) -> (w / h).toFloat() }

    override suspend fun renderPage(index: Int, widthPx: Int): ImageBitmap = withContext(one) {
        // Raw page-box maths, as on Android: a zero/non-finite side made the height
        // Int.MAX_VALUE and the pixel ByteArray overflowed/OOMed instead of failing
        // the page. Both sides capped at the texture limit.
        val (w, h) = sizes.getOrNull(index) ?: error("invalid page size")
        if (!w.isFinite() || !h.isFinite() || w <= 0.0 || h <= 0.0) error("invalid page size")
        val width = widthPx.coerceIn(1, 4096)
        val height = (width * h / w).toInt().coerceIn(1, 4096)
        autoreleasepool { pages[index].render(width, height) }
    }

    /** Nothing to close: the pages go with this object. */
    override fun close() = Unit
}

/** The box is the page before its rotation, which drawWithBox applies. */
private fun PDFPage.shownSize(): Pair<Double, Double> = boundsForBox(kPDFDisplayBoxCropBox).useContents {
    if (rotation() % 180 != 0L) size.height to size.width else size.width to size.height
}

/** On white: a PDF page has no background. */
private fun PDFPage.render(width: Int, height: Int): ImageBitmap {
    val (w, h) = shownSize()
    // renderPage checked its cached sizes; the box is re-read here, and a
    // zero/non-finite side would scale the context by Inf/NaN instead of
    // failing the page.
    if (!w.isFinite() || !h.isFinite() || w <= 0.0 || h <= 0.0) error("invalid page size")
    val pixels = ByteArray(width * height * 4) { -1 }
    pixels.usePinned {
        // Both creators can return null (memory pressure at the 4096px cap):
        // drawing into a null context crashed instead of failing the page,
        // and a throw from drawWithBox leaked both objects.
        val colors = CGColorSpaceCreateDeviceRGB() ?: error("can't render the page")
        try {
            val context = CGBitmapContextCreate(it.addressOf(0), width.toULong(), height.toULong(), 8u, width.toULong() * 4u, colors, CGImageAlphaInfo.kCGImageAlphaNoneSkipLast.value)
                ?: error("can't render the page")
            try {
                CGContextScaleCTM(context, width / w, height / h)
                drawWithBox(kPDFDisplayBoxCropBox, toContext = context)
            } finally {
                CGContextRelease(context)
            }
        } finally {
            CGColorSpaceRelease(colors)
        }
    }
    return Image.makeRaster(ImageInfo(width, height, ColorType.RGBA_8888, ColorAlphaType.OPAQUE), pixels, width * 4).toComposeImageBitmap()
}
